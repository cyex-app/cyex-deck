import type { CaptionCapabilities, CaptionRequest } from './contract.ts';

export function options(c: CaptionCapabilities) {
  const sources: CaptionRequest['source'][] = ['auto'];
  // On-device alone is what Automatic does: nothing to choose.
  if (c.native) sources.push('stream');
  if (c.native && c.onDevice) sources.push('onDevice');
  return {
    disabled: !c.native && !c.onDevice,
    language: !!c.languages.length,
    translate: c.translateToEnglish,
    sources,
  };
}
