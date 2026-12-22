import type { CaptionStatus } from './contract.ts';

export const t = {
  title:'Captions', cc:'CC', open:'Caption controls', disabled:'No captions in this build',
  show:'Show', original:'Original', en:'English', spoken:'Spoken language', source:'Source',
  auto:'Automatic', stream:'Stream', native:'Stream', onDevice:'On-device',
  contrast:'Contrast', custom:'Custom', adaptive:'Adaptive', solid:'Solid',
  size:'Text size', smaller:'Smaller text', larger:'Larger text', inherit:'Use default text size',
  position:'Position', positions:['Top','Middle','Bottom'], adjust:'Move and resize',
  reset:'Reset position', more:'More controls', settings:'All caption settings', back:'Back',
  width:'Width', opacity:'Background opacity', lines:'Maximum lines', color:'Text colour',
  background:'Background colour', outline:'Outline', none:'None', thin:'Thin', thick:'Thick',
  save:'Use current appearance as default', restore:'Restore inherited appearance',
  preview:'Meet me on the other side of the bridge', handle:'Drag to resize',
  help:'Drag to move, arrows to nudge, + or − to resize, Enter to apply, Escape to cancel',
  done:'Done', cancel:'Cancel', scenes:['Bright','Dark','Mixed','Busy'], font:'Font', weight:'Weight',
  align:'Alignment', start:'Start', center:'Centre', end:'End', resetAll:'Restore caption defaults',
  anchor:['Top left','Top centre','Top right','Middle left','Centre','Middle right','Bottom left','Bottom centre','Bottom right'],
  defaultHint:'Applies to streams that use your defaults', demo:'Sample captions',
  look:'Appearance', off:'Off', starting:'Starting…', noModel:'No model installed', noAudio:'No audio', noAudioNotice:'No audio to caption',
  unsupportedLanguage:'Language unavailable', failed:'Captions unavailable', listening:'Listening',
  search:'Find a language', recent:'Recently used', languages:'Languages', detected:'Detected',
  horizontal:'Horizontal', vertical:'Vertical', sample:'Preview background', settingsHint:'Text, position, language and contrast',
  weightNames:['Regular','Semibold','Bold'],
  quality:'Caption quality', standard:'Standard', accurate:'High accuracy',
  accurateHint:'More accurate, uses about 900 MB while captions are on. Best for one or two streams.',
  loadingAccurate:'Loading high accuracy…',
  translating:{ loading:'English is loading…', failed:'English unavailable, showing the original' },
};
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
 *  High accuracy model loads (up to about 15 s from a slow drive) the picture says so too. */
export function notice(s: CaptionStatus, accurate = false) {
  if (s.state === 'starting') return accurate ? t.loadingAccurate : '';
  return s.state === 'unavailable' && s.reason === 'noAudio' ? t.noAudioNotice : '';
}
