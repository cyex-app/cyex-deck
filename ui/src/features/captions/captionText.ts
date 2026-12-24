import type { CaptionStatus } from './contract.ts';

export const t = {
  title:'Captions', beta:'Beta', betaHint:'Captions are new and can be wrong or late.',
  cc:'CC', open:'Caption controls', disabled:'No captions in this build',
  show:'Show', original:'Original', en:'English', spoken:'Spoken language', source:'Source',
  auto:'Automatic', stream:'Stream', native:'Stream', onDevice:'On-device',
  box:'Box', custom:'Custom', adaptive:'Adaptive', solid:'Solid',
  size:'Text size', smaller:'Smaller text', larger:'Larger text', inherit:'Use default text size',
  position:'Position', positions:['Top','Middle','Bottom'], adjust:'Move and resize',
  reset:'Reset position', more:'More controls', settings:'All caption settings', back:'Back',
  width:'Width', opacity:'Background opacity', lines:'Maximum lines', color:'Text color',
  background:'Background color', outline:'Outline', none:'None', thin:'Thin', thick:'Thick',
  save:'Make this my default look', restore:'Back to my default look',
  preview:'Meet me on the other side of the bridge', handle:'Drag to resize',
  help:'Drag to move (hold Ctrl to place it freely), arrows to nudge, + or − to resize, Enter to apply, Escape to cancel',
  done:'Done', cancel:'Cancel', scenes:['Bright','Dark','Mixed','Busy'], font:'Font', captionFont:'Caption font', weight:'Weight',
  align:'Alignment', start:'Start', center:'Center', end:'End', resetAll:'Restore caption defaults',
  anchor:['Top left','Top center','Top right','Middle left','Center','Middle right','Bottom left','Bottom center','Bottom right'],
  defaultHint:'Streams you changed in their CC menu keep their own look.', demo:'Sample captions',
  languageHead:'Language', placeHead:'Position and size', textHead:'Text and background',
  look:'Appearance', off:'Off', starting:'Starting…', noModel:'No model installed', noAudio:'No audio', noAudioNotice:'No audio to caption',
  unsupportedLanguage:'Language unavailable', failed:'Captions unavailable', cantStart:'Captions can’t start. Install cyex deck again to repair them.',
  needsRuntime:'Captions need Microsoft’s Visual C++ Redistributable (x64). Install it, then turn them on again.', listening:'Listening',
  search:'Find a language', recent:'Recently used', languages:'Languages', detected:'Detected',
  horizontal:'Horizontal', vertical:'Vertical', sample:'Preview background', settingsHint:'Text, position, language and contrast',
  weightNames:['Regular','Semibold','Bold'],
  quality:'Caption quality', standard:'Standard', accurate:'High accuracy',
  accurateHint:'More accurate, uses about 900 MB while captions are on. Best for one or two streams.',
  loadingAccurate:'Loading high accuracy…',
  translating:{ loading:'English is loading…', failed:'English unavailable, showing the original',
    missing:'English isn’t downloaded yet' },
  // Pass 7: models are downloaded on first use.
  needsDownload:'Not downloaded yet', captions:'captions', inEnglish:'in English', translation:'English translation',
  once:'Downloads once, then runs on this PC.', download:'Download', goOn:'Continue', again:'Try again',
  waiting:'Waiting for another download', retrying:'Connection lost, trying again…',
  of:(done:string, total:string) => `${done} of ${total}`, left:(size:string) => `${size} left`,
  notYet:(name:string) => `${name} captions can’t be downloaded yet.`,
  problems:{
    offline:'Couldn’t reach the download server. Check your connection.',
    gone:'The download isn’t available right now.',
    wrong:'The download was damaged, so it wasn’t installed.',
    disk:'Couldn’t save the download. Check that the drive can be written to.',
    space:(need:string, free:string) => `Not enough space: it needs ${need} and ${free} is free.`,
  },
  modelsTitle:'Caption models', modelsHint:'Downloaded when you first turn on captions in a language.',
  noModels:'None yet. Press CC on a stream to get one.', noHost:'Captions can’t be downloaded in this version yet.',
  remove:'Remove', removing:'Removing…', removeInUse:'Click to stop its captions and remove it', removeTranslation:'Click to remove it and show the original', inUse:'In use',
  dismiss:'Dismiss', intoEnglish:(name:string) => `${name} to English`,
  total:(all:string, shared:string) => `${all} in total, ${shared} of it shared by all models.`,
  accurateLater:(size:string) => `Downloads ${size} the next time you turn on captions.`,
  licences:'Licenses', noText:'Couldn’t open that text.', licencesTitle:'Caption licenses', by:'by', sourcePage:'Source', changed:'Modified:',
  licencesLead:'Captions run on your PC with these models and tools. Their authors don’t endorse this app or the changes, and give no warranty.',
};
/** V118-65 What to expect of a language that isn't good yet. */
export const caveat = (tag?: string) => tag === 'fr' ? 'French is rough: it misses many words when people talk fast.' : '';
let names: Intl.DisplayNames | undefined;
export function language(tag: string) {
  if (tag === 'auto') return t.auto;
  names ??= new Intl.DisplayNames(['en'], { type:'language' });
  try { return names.of(tag) ?? tag; } catch { return tag; }
}
export function status(s: CaptionStatus) {
  if (s.state === 'unavailable') return t[s.reason];
  if (s.state !== 'listening') return t[s.state];
  const from = s.spoken ? language(s.spoken) : t.listening;
  if (s.translation && s.translation !== 'on') return from + ' · ' + t.translating[s.translation];
  return t[s.source] + ' · ' + from + (s.shown && s.shown !== s.spoken ? ' → ' + language(s.shown) : '');
}
/** Pass 4: what the picture says when CC is on but can't caption. Only a stream without sound
 *  gets a line there (it would otherwise look like captions that never come). Pass 5: while the
 *  High accuracy model loads (up to about 15 s from a slow drive) the picture says so too.
 *  V118-58 And when captions can't start on this PC at all. */
export function notice(s: CaptionStatus, accurate = false) {
  if (s.state === 'starting') return accurate ? t.loadingAccurate : '';
  if (s.state !== 'unavailable') return '';
  return s.reason === 'noAudio' ? t.noAudioNotice : s.reason === 'cantStart' || s.reason === 'needsRuntime' ? t[s.reason] : '';
}
