// Captions pass 7: the words around a model download.

import type { CaptionJob, CaptionOffer, CaptionProblem } from '../../ipc/captions';
import { formatBytes } from '../../lib/format.ts';
import { language, t } from './captionText.ts';

type Asked = Extract<CaptionOffer, { state: 'download' }>;

/** "Spanish captions", "Spanish captions in English", "English translation"… */
export function what(o: Pick<Asked, 'spoken' | 'speech' | 'english' | 'accurate'>): string {
  if (!o.speech) return t.translation;
  return `${language(o.spoken)} ${t.captions}${o.english ? ` ${t.inEnglish}` : ''}${o.accurate ? `, ${t.accurate.toLowerCase()}` : ''}`;
}

/** "135 MB", or what is left of a stopped download. */
export function amount(o: Pick<Asked, 'bytes' | 'left'>): string {
  return o.left < o.bytes ? t.left(formatBytes(o.left)) : formatBytes(o.bytes);
}

/** 0 to 1. */
export const part = (j: Pick<CaptionJob, 'done' | 'total'>) => (j.total > 0 ? Math.min(1, j.done / j.total) : 0);

export function progress(j: CaptionJob): string {
  if (j.state === 'waiting') return t.waiting;
  if (j.state === 'retrying') return t.retrying;
  return t.of(formatBytes(j.done), formatBytes(j.total));
}

export function problem(p: CaptionProblem): string {
  if (p.kind === 'space') return t.problems.space(formatBytes(p.need), formatBytes(p.free));
  return t.problems[p.kind];
}
