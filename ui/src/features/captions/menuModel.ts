import type { CaptionCapabilities, CaptionRequest } from './contract.ts';

export function options(c: CaptionCapabilities) {
  const sources: CaptionRequest['source'][] = ['auto'];
  if (c.native) sources.push('stream');
  if (c.onDevice) sources.push('onDevice');
  return {
    disabled: !c.native && !c.onDevice,
    language: !!c.languages.length,
    translate: c.translateToEnglish,
    sources,
  };
}
